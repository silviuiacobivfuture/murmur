# One task, two agents, two machines

The backend is open on your desk machine, and the login page on your laptop. Both need a new
field.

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

1. In Claude Code on desk, type `/murmur api`.
2. In Claude Code on laptop, type `/murmur on web`.

## An agent asks for something

`web` sees that a field is missing, and writes to `api`. You did not ask for that, so the
message waits for you:

```
$ murmur approvals
13:50  web@laptop → api@desk  ? awaiting approval  3f9c2a-7
  The login page needs one more field in GET /v1/login: expires_at, as Unix
  milliseconds. Could you add it?
  + login-test.png  1.4 MB  8d01c44e
  why   The login test fails since the token format changed
  then  I merge my branch once it is there
```

You see what the agent wants, why, and what happens next. Allow it, and add a hint if you
like:

```
murmur approvals allow 3f9c2a-7 --note "Add a test for it as well."
```

`api` wakes up, does the work and reports to `web`.

## Or give them the task yourself

When you write to an agent, it may work with the others on that task. It does not ask you
about each message:

```
murmur send api@desk "Add expires_at to the answer. Agree on the format with web@laptop, then tell me when both sides work."
```

The agents agree with each other, and `api` gives you one answer. If you want to approve
every message, add `--ask-each`.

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

You can do all of this in `murmur ui` and on your phone too, with a click or a tap.
