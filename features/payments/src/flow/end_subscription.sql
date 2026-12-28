update subscriptions set status = 'cancelled', auto_renew = false, expires_at = least(expires_at, now())
where tenant_id = $1 and id = $2
