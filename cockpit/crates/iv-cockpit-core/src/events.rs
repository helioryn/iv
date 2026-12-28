use anyhow::Result;
use iv_adapter::{scrub_payload, EventType, NormalizedEvent};
use rusqlite::{params, Connection};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Event {
    pub id: String,
    pub thread_id: String,
    pub session_id: Option<String>,
    pub seq: u64,
    pub ts: String,
    pub event_type: String,
    pub actor: String,
    pub payload_json: String,
    pub receipt_refs: Vec<String>,
}

pub struct EventLog<'a> {
    pub conn: &'a Connection,
}

impl<'a> EventLog<'a> {
    pub fn append(
        &self,
        thread_id: &str,
        session_id: Option<&str>,
        ev: &NormalizedEvent,
    ) -> Result<Event> {
        let id = Uuid::new_v4().to_string();
        let ts = ev.ts.to_rfc3339();
        let et = format!("{:?}", ev.event_type).to_lowercase();
        let payload = serde_json::to_string(&scrub_payload(ev.payload.clone()))?;
        // compute next seq
        let next_seq: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        let next_seq = next_seq as u64;
        // use provided seq if higher? spec: monotonic per thread; trust DB
        let seq = next_seq.max(ev.seq);
        self.conn.execute(
            "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json,parent_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, thread_id, session_id, seq as i64, ts, et, ev.actor, payload, ev.parent_id],
        )?;
        Ok(Event {
            id,
            thread_id: thread_id.to_string(),
            session_id: session_id.map(str::to_string),
            seq,
            ts,
            event_type: et,
            actor: ev.actor.clone(),
            payload_json: payload,
            receipt_refs: Vec::new(),
        })
    }

    pub fn append_json(
        &self,
        thread_id: &str,
        event_type: &str,
        actor: &str,
        payload: serde_json::Value,
    ) -> Result<Event> {
        self.append_json_with_receipts(thread_id, event_type, actor, payload, &[])
    }

    pub fn append_json_with_receipts(
        &self,
        thread_id: &str,
        event_type: &str,
        actor: &str,
        payload: serde_json::Value,
        receipt_refs: &[String],
    ) -> Result<Event> {
        let ev = NormalizedEvent {
            seq: 0,
            ts: chrono::Utc::now(),
            event_type: EventType::System,
            actor: actor.to_string(),
            payload,
            parent_id: None,
        };
        let id = Uuid::new_v4().to_string();
        let ts = ev.ts.to_rfc3339();
        let payload = serde_json::to_string(&scrub_payload(ev.payload.clone()))?;
        let refs_json = serde_json::to_string(receipt_refs)?;
        let next_seq: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(seq),0)+1 FROM event WHERE thread_id=?1",
            [thread_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO event (id,thread_id,session_id,seq,ts,event_type,actor,payload_json,parent_id,receipt_refs) VALUES (?1,?2,NULL,?3,?4,?5,?6,?7,NULL,?8)",
            params![id, thread_id, next_seq, ts, event_type, actor, payload, refs_json],
        )?;
        Ok(Event {
            id,
            thread_id: thread_id.to_string(),
            session_id: None,
            seq: next_seq as u64,
            ts,
            event_type: event_type.to_string(),
            actor: actor.to_string(),
            payload_json: payload,
            receipt_refs: receipt_refs.to_vec(),
        })
    }

    pub fn list(&self, thread_id: &str) -> Result<Vec<Event>> {
        let mut stmt = self.conn.prepare("SELECT id,thread_id,session_id,seq,ts,event_type,actor,payload_json,receipt_refs FROM event WHERE thread_id=?1 ORDER BY seq")?;
        let rows = stmt.query_map([thread_id], |r| {
            let refs: Option<String> = r.get(8)?;
            Ok(Event {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                session_id: r.get(2)?,
                seq: r.get::<_, i64>(3)? as u64,
                ts: r.get(4)?,
                event_type: r.get(5)?,
                actor: r.get(6)?,
                payload_json: r.get(7)?,
                receipt_refs: refs
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default(),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}
