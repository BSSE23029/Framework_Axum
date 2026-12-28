-- A phone shared between accounts keeps one token: it moves to whoever registered it last.
with mine as (select device_id from sessions where id = $1)
update devices d set push_token = case when d.id = mine.device_id then $2 end
from mine
where d.id = mine.device_id or d.push_token = $2
