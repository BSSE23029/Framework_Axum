with recursive above as (
    select id, senior_id from designations where id = $4 and tenant_id = $1
    union
    select d.id, d.senior_id from designations d join above a on d.id = a.senior_id
)
update designations set name = $3, senior_id = $4, attributes = coalesce($5, attributes)
where tenant_id = $1 and id = $2
  and ($4::bigint is null or (exists (select 1 from above) and not exists (select 1 from above where id = $2)))
returning id, name, senior_id, attributes
