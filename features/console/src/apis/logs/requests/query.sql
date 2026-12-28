select id::text as id, method, path, status, duration_ms, client_ip, user_id, tenant_id, payload, created_at from request_log
