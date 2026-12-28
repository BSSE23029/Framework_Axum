select distinct p.name
from user_roles ur
join role_permissions rp on rp.role_id = ur.role_id
join permissions p on p.id = rp.permission_id
where ur.user_id = $1 and ur.tenant_id = $2 and ur.active
order by p.name
