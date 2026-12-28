select
  (select count(*) from tenants) as "tenants!",
  (select count(*) from users) as "users!",
  (select count(*) from users where active) as "active_users!",
  (select count(*) from roles) as "roles!",
  (select count(*) from permissions) as "permissions!",
  (select count(*) from sessions where revoked_at is null and expires_at > now()) as "live_sessions!"
