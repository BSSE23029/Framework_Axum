select p.group_name as "value!", coalesce(t.body, p.group_name) as "label!" from permissions p
left join translations t on t.tenant_id = $1 and t.entity = 'permission_groups' and t.key = p.group_name and t.field = 'name' and t.language = $2
group by p.group_name, t.body order by 2
