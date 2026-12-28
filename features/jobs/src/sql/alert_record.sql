insert into ops_alert_throttle (kind, sent_at) values ($1, now())
on conflict (kind) do update set sent_at = now()
