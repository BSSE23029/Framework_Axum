with u as (
    insert into users (email, full_name, password_hash) values (lower($1), $2, $3)
    returning id
), granted as (
    insert into user_roles (user_id, role_id, tenant_id)
    select u.id, r.id, t.id from u, roles r, tenants t where r.name = 'member' and t.name = 'default'
)
select id as "id!" from u
