with shared as (
    select not $3::bool and exists (
        select 1 from user_roles where user_id = $1 and tenant_id <> $2 and active) as yes
), account as (
    update users set active = false from shared where users.id = $1 and not shared.yes
), links as (
    update user_roles set active = false from shared
    where user_id = $1 and tenant_id = $2 and shared.yes
    returning user_roles.id
), cleared as (
    delete from user_role_permissions where user_role_id in (select id from links)
)
select not yes as "account!" from shared
