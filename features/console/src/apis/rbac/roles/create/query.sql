with role as (
  insert into roles (name, seniority) values ($1, $2) returning id, name, seniority
), audit as (
  insert into admin_audit (user_id, tenant_id, action, target) select $3::bigint, $4::bigint, 'role.create', name from role
)
select id, name, seniority from role
