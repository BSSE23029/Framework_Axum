with wanted (entity, key, text) as (
  select 'roles', id::text, name from roles
  union all select 'permissions', id::text, name from permissions
  union all select distinct 'permission_groups', group_name, group_name from permissions
  union all select 'departments', id::text, name from departments where tenant_id = $1
  union all select 'designations', id::text, name from designations where tenant_id = $1
  union all select 'enum:' || t.typname, e.enumlabel, e.enumlabel from pg_type t join pg_enum e on e.enumtypid = t.oid
)
select entity as "entity!", key as "key!", text as "text!", count(*) over () as "total!"
from wanted w
where not exists (select 1 from translations t where t.tenant_id = $1 and t.entity = w.entity and t.key = w.key and t.field = 'name' and t.language = $2)
order by entity, key
limit $3
