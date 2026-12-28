delete from role_permissions where role_id = $1 and permission_id <> all($2)
