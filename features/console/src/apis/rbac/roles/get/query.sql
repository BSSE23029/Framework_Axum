select id, name, seniority, attributes,
       array(select p.name from role_permissions rp join permissions p on p.id = rp.permission_id
             where rp.role_id = roles.id order by p.name) as "permissions!"
from roles where id = $1
