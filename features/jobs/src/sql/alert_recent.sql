select exists (
    select 1 from ops_alert_throttle
    where kind = $1 and sent_at > now() - make_interval(secs => $2::float8)
) as "recent!"
