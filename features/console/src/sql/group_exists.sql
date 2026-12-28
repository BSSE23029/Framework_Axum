select exists (select 1 from permissions where group_name = $1) as "exists!"
