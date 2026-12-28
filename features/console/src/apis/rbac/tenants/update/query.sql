with recursive above as (
    select id, parent_id from tenants where id = $3
    union
    select t.id, t.parent_id from tenants t join above a on t.id = a.parent_id
)
update tenants set name = $2, parent_id = $3
where id = $1 and (name <> 'default' or name = $2) and not exists (select 1 from above where id = $1)
returning id, name, parent_id
