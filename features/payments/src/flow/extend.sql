update subscriptions set
    status = 'active', plan_id = $3, next_plan_id = null,
    method_id = coalesce($6::bigint, method_id), auto_renew = auto_renew or $6::bigint is not null,
    expires_at = greatest(expires_at, coalesce($4, greatest(expires_at, now()) + make_interval(days => $5)))
where tenant_id = $1 and id = $2
returning expires_at
