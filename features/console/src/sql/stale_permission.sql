update sessions set needs_refresh = true where revoked_at is null and user_id in (
    select ur.user_id from user_roles ur join role_permissions rp on rp.role_id = ur.role_id
    where ur.active and rp.permission_id = $1
    union
    select ur.user_id from user_roles ur join user_role_permissions o on o.user_role_id = ur.id
    where ur.active and o.permission_id = $1)
