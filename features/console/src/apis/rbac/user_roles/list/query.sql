select ur.id, ur.user_id, ur.role_id, ur.tenant_id, ur.department_id, ur.designation_id, ur.scope, ur.active
from user_roles ur where ur.tenant_id = $1
