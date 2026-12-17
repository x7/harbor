use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ironrdp_client::output_channel::OutputEventReceiver;
use ironrdp_client::rdp::{AutoReconnectDecision, RdpClient, RdpOutputEvent};
use ironrdp_pdu::rdp::server_error_info::ErrorInfo;

use crate::frame::Area;
use crate::{Cursor, Failure, Phase, Shared, failure};

type Reason = Arc<Mutex<Option<ErrorInfo>>>;

static CURSORS: AtomicU64 = AtomicU64::new(1);

pub(crate) fn run(client: RdpClient, receiver: OutputEventReceiver, shared: Shared, reason: Reason) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let end = match runtime {
        Ok(rt) => rt.block_on(drive(client, receiver, &shared)),
        Err(e) => Some(Failure::new(failure::Cause::Other, "Could not start the session", e.to_string())),
    };
    let told = reason.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(failure::from_info);
    shared.update(|s| {
        s.question = None;
        s.phase = Phase::Ended(told.or(end).unwrap_or_else(Failure::closed));
    });
}

async fn drive(client: RdpClient, mut receiver: OutputEventReceiver, shared: &Shared) -> Option<Failure> {
    let local = tokio::task::LocalSet::new();
    let reading = async {
        let mut end = None;
        while let Some(event) = receiver.recv().await {
            end = handle(event, shared).or(end);
        }

        end
    };

    local.run_until(async { tokio::join!(client.run(), reading).1 }).await
}

fn handle(event: RdpOutputEvent, shared: &Shared) -> Option<Failure> {
    match event {
        RdpOutputEvent::Connected => shared.update(|s| s.phase = Phase::Connected),
        RdpOutputEvent::AutoReconnected => shared.update(|s| {
            s.phase = Phase::Connected;
            s.reconnects += 1;
        }),
        RdpOutputEvent::AutoReconnecting { response, .. } => {
            let _ = response.send(AutoReconnectDecision::Continue);
            shared.update(|s| s.phase = Phase::Reconnecting);
        }
        RdpOutputEvent::DisplayResizeFallback(why) => {
            log::info!("resizing by reconnecting: {why:?}");
            shared.update(|s| {
                s.phase = Phase::Reconnecting;
                s.reconnects += 1;
            });
        }
        RdpOutputEvent::DesktopUpdate(update) => {
            let (pixels, width, height, region) = update.into_parts();
            let area = Area {
                x: region.left.into(),
                y: region.top.into(),
                w: usize::from(region.right - region.left) + 1,
                h: usize::from(region.bottom - region.top) + 1,
            };
            shared.update(|s| s.frame.patch((width.get().into(), height.get().into()), area, &pixels));
        }
        RdpOutputEvent::PointerDefault => shared.update(|s| s.cursor = Cursor::Default),
        RdpOutputEvent::PointerHidden => shared.update(|s| s.cursor = Cursor::Hidden),
        RdpOutputEvent::PointerBitmap(shape) => {
            let cursor = Cursor::Image {
                id: CURSORS.fetch_add(1, Ordering::Relaxed),
                width: shape.width,
                height: shape.height,
                hot: (shape.hotspot_x, shape.hotspot_y),
                rgba: shape.bitmap_data.as_slice().into(),
            };
            shared.update(|s| s.cursor = cursor);
        }
        RdpOutputEvent::NetworkCharacteristics { average_rtt_ms, .. } => shared.update(|s| s.latency = Some(average_rtt_ms)),
        RdpOutputEvent::KeyboardIndicators(on) => {
            log::debug!("remote lock keys: {on:?}");
        }
        RdpOutputEvent::LogonError(info) => log::warn!("logon notice: {info:?}"),
        other => return failure::from_end(other),
    }

    None
}
