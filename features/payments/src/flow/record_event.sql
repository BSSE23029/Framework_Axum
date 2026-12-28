insert into webhook_events (gateway, event_id) values ($1, $2) on conflict do nothing
