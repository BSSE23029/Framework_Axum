update users set
    email = coalesce(lower($2), email),
    full_name = coalesce($3, full_name),
    phone = coalesce($4, phone),
    language = coalesce($5, language),
    active = coalesce($6, active)
where id = $1
returning id, email, phone, full_name, language, active
