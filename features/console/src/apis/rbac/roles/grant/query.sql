with granted as (
  insert into role_permissions (role_id, permission_id) values ($1, $2)
  on conflict (role_id, permission_id) do update set role_id = excluded.role_id
  returning role_id, permission_id
), audit as (
  insert into admin_audit (user_id, tenant_id, action, target)
  select $3::bigint, $4::bigint, 'role.grant', role_id::text || ':' || permission_id::text from granted
), stale as (
  update sessions set needs_refresh = true
  where revoked_at is null and user_id in (select user_id from user_roles where role_id = $1 and active)
)
select role_id, permission_id from granted
