insert into signup_codes (email, device_uid, code_hash, expires_at)
select $1::text, $2::text, $3::text, now() + interval '5 minutes'
where not exists (select 1 from users where email = $1)
  and not exists (select 1 from signup_codes where email = $1 and created_at > now() - interval '60 seconds')
  and (select count(*) from signup_codes
       where email = $1 and used_at is null and created_at > now() - interval '1 hour') < 3
returning id
