with mine as (
    select ur.id, ur.role_id, ur.tenant_id, r.name as role_name from user_roles ur join roles r on r.id = ur.role_id
    where ur.user_id = $1 and ur.active
), held as (
    -- Role permissions less those taken from the assignment, plus those added to it (as the gate reads them).
    select mine.id, p.name from mine join role_permissions rp on rp.role_id = mine.role_id
    join permissions p on p.id = rp.permission_id
    where not exists (select 1 from user_role_permissions o
        where o.user_role_id = mine.id and o.permission_id = p.id and not o.allowed)
    union
    select mine.id, p.name from mine join user_role_permissions o on o.user_role_id = mine.id and o.allowed
    join permissions p on p.id = o.permission_id
), named as (
    select id, name from held
    union
    -- The Node client shows its menus by these names; `admin` covers them here.
    select held.id, verb || '_' || t from held
    cross join unnest(array['view', 'add', 'update', 'delete']) as verb
    cross join unnest(array['users', 'roles', 'permissions', 'permission_groups', 'departments', 'designations']) as t
    where held.name = 'admin'
)
select json_build_object(
    'user', json_build_object('user_id', u.id, 'email', u.email, 'first_name', split_part(u.full_name, ' ', 1),
        'last_name', trim(substr(u.full_name, length(split_part(u.full_name, ' ', 1)) + 1)),
        'phone_no', u.phone, 'user_image', null),
    'user_roles_designations_departments', coalesce((
        select json_agg(json_build_object('user_role_designation_department_id', mine.id, 'role_name', mine.role_name,
            'designation_name', '', 'department_name', t.name) order by mine.id)
        from mine join tenants t on t.id = mine.tenant_id), '[]'),
    'user_devices', coalesce((select json_agg(json_build_object('user_device_id', d.id, 'device_identifier', d.device_uid,
        'device_name', d.platform, 'os_version', '', 'updated_at', d.created_at))
        from devices d where d.user_id = u.id), '[]'),
    'user_permissions', coalesce((select json_object_agg(x.id, x.names) from (
        select id, json_agg(name) as names from named group by id) x), '{}')
) as "profile!"
from users u where u.id = $1
