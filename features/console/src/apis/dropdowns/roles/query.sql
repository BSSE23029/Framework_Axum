select d.id as "value!", coalesce(t.body, d.name) as "label!" from roles d
left join translations t on t.tenant_id = $1 and t.entity = 'roles' and t.key = d.id::text and t.field = 'name' and t.language = $2
order by 2
