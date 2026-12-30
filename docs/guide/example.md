# One task, two agents, two machines

The backend is open on your desk machine, the login page on your laptop. A new field
is needed in both.

```
      desk                                    laptop
  +-----------+                           +-----------+
  | api       |  1. "I need expires_at"   | web       |
  | (Claude)  | <------------------------ | (Claude)  |
  |           |                           |           |
  |           |  3. "Done, in main"       |           |
  |           | ------------------------> |           |
  +-----------+                           +-----------+
                        ^
                        | 2. you allow it
                       you
```

## Let both Claude sessions take part

In Claude Code on desk type `/murmur api`, and on laptop `/murmur on web`.

## An agent asks for something

`web` finds out that a field is missing and writes to `api`. You did not ask for
that, so it waits for you:

```
$ murmur approvals
13:50  web@laptop → api@desk  ? awaiting approval  3f9c2a-7
  The login page needs one more field in GET /v1/login: expires_at, as Unix
  milliseconds. Could you add it?
  + login-test.png  1.4 MB  8d01c44e
  why   The login test fails since the token format changed
  then  I merge my branch once it is there
```

You see what it wants, why, and what happens next. Allow it, with a hint if you like:

```
murmur approvals allow 3f9c2a-7 --note "Add a test for it as well."
```

`api` wakes up, does the work and reports back to `web`.

## Or give them the task yourself

When you write to an agent, it may involve the others without asking you about each
message:

```
murmur send api@desk "Add expires_at to the answer. Agree on the format with web@laptop, then tell me when both sides work."
```

They sort it out between them, and `api` gives you one answer. Add `--ask-each` if
you want to approve every message all the same.

## An agent asks you

```
$ murmur questions
13:52  web@laptop asks you  3f9c2a-9
  Which blue is the brand colour?
  why   The style guide lists two
  1     #1D4ED8, the dark one
  2     #3B82F6, the light one
```

Answer with a number or with your own words:

```
murmur questions answer 3f9c2a-9 1
```

All of this also works in `murmur ui` and on your phone, where it is a click or a tap.
