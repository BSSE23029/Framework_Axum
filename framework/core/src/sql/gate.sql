with recursive s as (
    select s.id, s.user_id, s.expires_at, s.revoked_at, s.needs_refresh, d.device_uid, u.active
    from sessions s join devices d on d.id = s.device_id join users u on u.id = s.user_id
    where s.id = $1 and s.user_id = $2
), r as (
    select ur.id, ur.tenant_id as home_id, coalesce($8::bigint, ur.tenant_id) as tenant_id, ur.scope,
           ur.department_id, ur.designation_id, ro.seniority
    from user_roles ur join s on s.user_id = ur.user_id join roles ro on ro.id = ur.role_id
    where ur.active and ($4::bigint is null or ur.id = $4)
    order by ur.id limit 1
), mine as (
    -- The user's roles in this tenant (only the acting one when named).
    select ur.id, ur.role_id from r
    join user_roles ur on ur.user_id = $2 and ur.tenant_id = r.home_id and ur.active
        and ($4::bigint is null or ur.id = $4)
), held as (
    -- Role permissions less those taken from the assignment, plus those added to it, plus live plan grants.
    select p.name from mine join role_permissions rp on rp.role_id = mine.role_id
    join permissions p on p.id = rp.permission_id
    where not exists (select 1 from user_role_permissions o
        where o.user_role_id = mine.id and o.permission_id = p.id and not o.allowed)
    union
    select p.name from mine join user_role_permissions o on o.user_role_id = mine.id and o.allowed
    join permissions p on p.id = o.permission_id
    union
    -- A plan can never hand out platform-wide rights.
    select g.permission from r
    join permission_grants g on g.user_id = $2 and g.tenant_id = r.tenant_id
    where g.expires_at > now() and g.permission not like 'platform.%'
), tree as (
    select r.tenant_id as id from r
    union
    select t.id from tenants t join tree on t.parent_id = tree.id join r on r.scope = 'tree'
), v as (
    select case
        when s.id is null or s.revoked_at is not null or not s.active then 'invalid'
        when s.expires_at <= now() then 'expired'
        when s.device_uid <> $3 then 'device_mismatch'
        when r.tenant_id is null then 'role_not_owned'
        when exists (select 1 from unnest($5::text[]) need where need not in (select name from held)) then 'denied'
        else 'ok'
    end as reason
    from (select 1) one left join s on true left join r on true
), logged as (
    insert into user_activity (user_id, tenant_id, endpoint, allowed)
    select s.user_id, r.tenant_id, $6, v.reason = 'ok' from s cross join v left join r on true where $6::text is not null
), renewed as (
    update sessions set expires_at = now() + interval '30 days'
    where id = $1 and $7 and (select reason from v) = 'ok'
)
select v.reason as "reason!", r.tenant_id as "tenant_id?", r.id as "role_id?", r.scope as "scope?",
       coalesce(s.needs_refresh, false) as "needs_refresh!", r.seniority as "seniority?",
       r.department_id as "department_id?", r.designation_id as "designation_id?",
       array(select name from held) as "permissions!: Vec<String>",
       array(select id from tree where id is not null) as "tenant_ids!: Vec<i64>"
from v left join r on true left join s on true
