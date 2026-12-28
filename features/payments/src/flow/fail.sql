update transactions set status = 'failed', updated_at = now()
where tenant_id = $1 and reference = $2 and status = 'pending'
