update renewals set state = $3, next_try_at = now() + interval '12 hours'
where subscription_id = $1 and period_end = $2
