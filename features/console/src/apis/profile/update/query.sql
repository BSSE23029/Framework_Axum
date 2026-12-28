update users set full_name = coalesce($2, full_name), phone = coalesce($3, phone), language = coalesce($4, language)
where id = $1
returning phone, full_name, language
