select seniority, exists (
    select 1 from role_permissions rp join permissions p on p.id = rp.permission_id
    where rp.role_id = roles.id and (p.name like 'platform.%' or p.name <> all($2::text[]))
) as "unheld!"
from roles where id = $1
