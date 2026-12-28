select exists (
    select 1 from users where case $1::text when 'email' then email = lower($2) else phone = $2 end
) as "exists!"
