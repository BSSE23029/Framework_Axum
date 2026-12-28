update transactions set status = $3, updated_at = now() where tenant_id = $1 and id = $2
