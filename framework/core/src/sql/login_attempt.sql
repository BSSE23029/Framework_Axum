-- Counted before the password is checked, so parallel guesses cannot slip through.
insert into login_attempts as a (email, attempts, locked_until)
values (lower($1), 1, now() + interval '15 minutes')
on conflict (email) do update set
    attempts = case when a.locked_until <= now() then 1 else a.attempts + 1 end,
    locked_until = case when a.locked_until <= now() or a.attempts < 5
        then now() + interval '15 minutes' else a.locked_until end
returning attempts
