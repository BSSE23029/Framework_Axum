update transactions set inquired_at = now()
where tenant_id = $1 and id = $2 and status = 'pending' and gateway = 'jazzcash'
    and (inquired_at is null or inquired_at < now() - interval '60 seconds')
returning reference, created_at
