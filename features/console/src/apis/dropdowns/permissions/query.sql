select d.id as "value!", coalesce(t.body, d.name) as "label!" from permissions d
left join translations t on t.tenant_id = $1 and t.entity = 'permissions' and t.key = d.id::text and t.field = 'name' and t.language = $2
order by 2
