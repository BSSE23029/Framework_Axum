insert into role_permissions (role_id, permission_id)
select $1, id from permissions where id = any($2)
on conflict do nothing
