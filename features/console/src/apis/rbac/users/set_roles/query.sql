with off as (
    update user_roles set active = false where user_id = $1 and tenant_id = $2 and role_id <> all($3) returning id
)
delete from user_role_permissions where user_role_id in (select id from off)
