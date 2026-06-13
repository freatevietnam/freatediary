use actix_web::web;
use actix_web::HttpResponse;
use futures_util::stream::select;
use serde::Serialize;
use tokio::sync::broadcast;
use tokio_stream::wrappers::{BroadcastStream, IntervalStream};
use tokio_stream::StreamExt;

#[derive(Clone, Serialize, Debug)]
pub struct LiveEvent {
    #[serde(rename = "type")]
    pub event_type: String,
}

pub type EventBus = broadcast::Sender<LiveEvent>;

pub fn create_event_bus() -> EventBus {
    let (tx, _) = broadcast::channel(100);
    tx
}

pub fn notify(events: &EventBus, event_type: &str) {
    let _ = events.send(LiveEvent {
        event_type: event_type.to_string(),
    });
}

pub async fn sse_handler(events: web::Data<EventBus>) -> HttpResponse {
    let rx = events.subscribe();
    let event_stream = BroadcastStream::new(rx).map(|result| -> Result<web::Bytes, actix_web::Error> {
        match result {
            Ok(event) => {
                let json = serde_json::to_string(&event).unwrap_or_default();
                Ok(web::Bytes::from(format!(
                    "event: {}\ndata: {}\n\n",
                    event.event_type, json
                )))
            }
            Err(_) => Ok(web::Bytes::from(": ignored\n\n")),
        }
    });

    let heartbeat = IntervalStream::new(tokio::time::interval(
        std::time::Duration::from_secs(30),
    ))
    .map(|_| -> Result<web::Bytes, actix_web::Error> { Ok(web::Bytes::from(": heartbeat\n\n")) });

    let combined = select(event_stream, heartbeat);

    HttpResponse::Ok()
        .insert_header(("Content-Type", "text/event-stream"))
        .insert_header(("Cache-Control", "no-cache"))
        .insert_header(("Connection", "keep-alive"))
        .insert_header(("Access-Control-Allow-Origin", "*"))
        .streaming(combined)
}
