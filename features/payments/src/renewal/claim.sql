insert into renewals (tenant_id, subscription_id, period_end, reference) values ($1, $2, $3, $4)
on conflict (subscription_id, period_end) do update
    set attempts = renewals.attempts + 1, reference = excluded.reference, state = 'charging'
    where renewals.state = 'failed' and renewals.next_try_at <= now() and renewals.attempts < 3
returning attempts
