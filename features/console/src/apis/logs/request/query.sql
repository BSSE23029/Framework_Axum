select r.id::text as id, r.method as method, r.path as path, r.status, r.duration_ms, r.client_ip, r.user_id, r.tenant_id, r.payload, r.created_at as created_at,
  coalesce((select jsonb_agg(jsonb_build_object('code', e.code, 'detail', e.detail, 'created_at', e.created_at) order by e.id)
    from error_log e where e.request_id = r.id), '[]') as errors
from request_log r
where r.id::text = $1
