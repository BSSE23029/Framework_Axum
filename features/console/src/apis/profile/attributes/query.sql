select distinct on (a.item->>'label') a.item->>'label' as "label!", coalesce(a.item->'value', 'null') as "value!"
from user_roles ur
join roles r on r.id = ur.role_id
left join departments dp on dp.id = ur.department_id
left join designations ds on ds.id = ur.designation_id
cross join lateral (
    select 1 as rank, item from jsonb_array_elements(ds.attributes) item
    union all select 2, item from jsonb_array_elements(dp.attributes) item
    union all select 3, item from jsonb_array_elements(r.attributes) item
) a
where ur.id = $1
order by a.item->>'label', a.rank
