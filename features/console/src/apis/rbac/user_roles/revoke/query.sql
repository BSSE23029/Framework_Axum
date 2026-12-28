-- Extras and removals go with the link, so re-assigning starts from the role alone.
with off as (
    update user_roles set active = false where id = $1
    returning id, user_id, role_id, tenant_id, department_id, designation_id, scope, active
), cleared as (
    delete from user_role_permissions where user_role_id in (select id from off)
)
select id as "id!", user_id as "user_id!", role_id as "role_id!", tenant_id as "tenant_id!",
       department_id, designation_id, scope as "scope!", active as "active!" from off
