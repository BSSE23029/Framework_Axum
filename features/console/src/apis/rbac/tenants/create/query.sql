with tenant as (
    insert into tenants (name, parent_id, database_url) values ($1, $2, $3) returning id, name, parent_id
), owner as (
    insert into user_roles (user_id, role_id, tenant_id)
    select $4::bigint, r.id, t.id from tenant t, roles r where r.name = 'admin'
)
select id as "id!", name as "name!", parent_id from tenant
