select id, user_id, role_id, tenant_id, department_id, designation_id, scope, active
from user_roles where user_id = $1 and tenant_id = $2 order by id
