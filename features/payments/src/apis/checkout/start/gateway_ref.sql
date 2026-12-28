update transactions set gateway_ref = $1, updated_at = now() where tenant_id = $2 and id = $3
