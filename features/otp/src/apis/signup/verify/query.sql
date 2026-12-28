-- One statement: count the failure, or spend the code and create the account.
with latest as (
    select id, code_hash = $3 as matches from signup_codes
    where email = $1 and device_uid = $2 and used_at is null and expires_at > now() and failures < 5
    order by id desc limit 1 for update
), failed as (
    update signup_codes set failures = failures + 1 where id in (select id from latest where not matches)
), spent as (
    update signup_codes set used_at = now() where id in (select id from latest where matches) returning id
), u as (
    insert into users (email, full_name, password_hash) select $1, $4, $5 from spent returning id
), granted as (
    insert into user_roles (user_id, role_id, tenant_id)
    select u.id, r.id, t.id from u, roles r, tenants t where r.name = 'member' and t.name = 'default'
)
select (select id from u) as user_id
