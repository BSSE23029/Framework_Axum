-- Users for the Newman run; every password is "newman-pass-123". Scratch databases only.
insert into tenants (name) values ('second');
insert into users (email, full_name, password_hash)
select 'dev.by.raza+nm-' || name || '@gmail.com', name,
       '$argon2id$v=19$m=19456,t=2,p=1$cQhPSW3TMrcoyNsYbGAgHg$mip8FMcGoGiftz0eMzClVuKRgpI8Edp0OH4hdPiI3hE'
from unnest(array['platform', 'admin', 'member', 'second']) as name;
insert into user_roles (user_id, role_id, tenant_id)
select u.id, r.id, v.tenant from (values ('platform', 'admin', 1), ('platform', 'platform_admin', 1), ('admin', 'admin', 1),
    ('member', 'member', 1), ('second', 'admin', 2)) as v(name, role, tenant)
join users u on u.email = 'dev.by.raza+nm-' || v.name || '@gmail.com' join roles r on r.name = v.role;
insert into template_channels (tenant_id, name) values (1, 'email');
