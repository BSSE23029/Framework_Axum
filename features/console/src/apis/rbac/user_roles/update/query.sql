update user_roles set department_id = $2, designation_id = $3, scope = $4
where id = $1
  and ($2::bigint is null or exists (select 1 from departments d where d.id = $2 and d.tenant_id = user_roles.tenant_id))
  and ($3::bigint is null or exists (select 1 from designations d where d.id = $3 and d.tenant_id = user_roles.tenant_id))
returning id, user_id, role_id, tenant_id, department_id, designation_id, scope, active
