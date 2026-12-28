insert into users (email, full_name, phone, language, password_hash)
values (lower($1), $2, $3, coalesce($4, 'en'), $5)
returning id, email, phone, full_name, language, active
