select exists (select 1 from users where id = $1) as "exists!",
       exists (select 1 from user_roles where user_id = $1 and tenant_id = $2) as "member!",
       coalesce((select min(r.seniority) from user_roles ur join roles r on r.id = ur.role_id
                 where ur.user_id = $1 and ur.tenant_id = $2), 2147483647) as "seniority!",
       exists (select 1 from user_roles where user_id = $1 and tenant_id <> $2 and active) as "elsewhere!",
       exists (select 1 from user_roles ur join role_permissions rp on rp.role_id = ur.role_id
               join permissions p on p.id = rp.permission_id
               where ur.user_id = $1 and ur.active and p.name like 'platform.%') as "platform!"
