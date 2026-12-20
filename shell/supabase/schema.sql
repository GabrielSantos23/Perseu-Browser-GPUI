-- Perseus accounts and sync (src/account.rs). Run once in the Supabase project's SQL editor.
-- Sign-in is Supabase Auth's email code: Authentication › Email Templates › Magic Link must show {{ .Token }}.

-- Each account's card: its number in the order people joined, its name, when it joined, its cohort and title.
create table public.profiles (
  id uuid primary key references auth.users on delete cascade,
  number integer generated always as identity unique,
  name text not null default '' check (char_length(name) <= 40),
  joined_at timestamptz not null default now(),
  cohort integer not null default 3,
  title text not null default 'Beta tester'
);
alter table public.profiles enable row level security;
create policy "own profile: read" on public.profiles for select using (auth.uid() = id);
-- Only the name is the person's to change; the number, the date, the cohort and the title are kept by us.
revoke update on public.profiles from authenticated, anon;
grant update (name) on public.profiles to authenticated;
create policy "own profile: rename" on public.profiles for update using (auth.uid() = id) with check (auth.uid() = id);

-- A new account gets its card, named after its email until it's renamed.
create function public.new_profile() returns trigger language plpgsql security definer set search_path = '' as $$
begin
  insert into public.profiles (id, name) values (new.id, left(split_part(new.email, '@', 1), 40));
  return new;
end $$;
create trigger on_auth_user_created after insert on auth.users for each row execute function public.new_profile();

-- What's synced: one document per kind (history, bookmarks, folders, extensions), merged on each computer.
create table public.sync_items (
  user_id uuid not null references auth.users on delete cascade default auth.uid(),
  kind text not null check (kind in ('history', 'bookmarks', 'folders', 'extensions')),
  data jsonb not null default '[]',
  primary key (user_id, kind)
);
alter table public.sync_items enable row level security;
create policy "own sync: all" on public.sync_items for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- The trigger function runs as its owner on insert; nobody needs to call it through /rest/v1/rpc.
revoke execute on function public.new_profile() from public, anon, authenticated;
-- TRUNCATE skips RLS; the app never needs it.
revoke truncate on public.profiles, public.sync_items from anon, authenticated;
