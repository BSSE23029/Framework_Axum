select d.id as "value!", coalesce(t.body, d.name) as "label!" from designations d
left join translations t on t.tenant_id = $1 and t.entity = 'designations' and t.key = d.id::text and t.field = 'name' and t.language = $2
where d.tenant_id = $1
order by 2
