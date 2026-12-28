insert into user_roles (user_id, role_id, tenant_id, department_id, designation_id, scope)
select $1::bigint, $2::bigint, $3::bigint, $4::bigint, $5::bigint, coalesce($6::text, 'tenant')
where ($4::bigint is null or exists (select 1 from departments where id = $4 and tenant_id = $3))
  and ($5::bigint is null or exists (select 1 from designations where id = $5 and tenant_id = $3))
on conflict (user_id, role_id, tenant_id) do update set
    active = true,
    department_id = coalesce($4, user_roles.department_id),
    designation_id = coalesce($5, user_roles.designation_id),
    scope = coalesce($6, user_roles.scope)
returning id, user_id, role_id, tenant_id, department_id, designation_id, scope, active
