-- Password guesses per address, whether or not an account exists.
create table login_attempts (
    email text primary key,
    attempts int not null,
    locked_until timestamptz not null
);
