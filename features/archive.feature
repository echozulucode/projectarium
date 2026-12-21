@archive
Feature: Archive a finished project
  As a developer putting a finished project away
  I want one action that cleans it, saves its source in a ZIP and removes the folder
  So that I free its space without losing the work or zipping it by hand

  Archive is Clean or Deep clean, then a verified ZIP in the archive folder, then
  removal of the project folder. The ZIP holds the source as it was. It leaves
  out Git metadata, secrets and anything a tool can recreate, and says so.
  Scenarios tagged @wip describe the owner's goal ahead of the product.

  Rule: The ZIP holds the developer's source and nothing a tool recreates

    @wip
    Scenario: Tool output and Git metadata are left out on purpose
      Given a project has source files, installed packages, build output, caches and Git metadata
      When the developer archives the project
      Then the ZIP holds the source files
      And the review lists the left-out folders as expected omissions, not as problems

    Scenario: Secrets stay out of the archive
      Given a project has an environment file and a private key
      When the developer archives the project
      Then the review says those files are left out
      And the ZIP does not contain them

    @wip
    Scenario: The developer chooses how deep to clean before archiving
      Given a project has untracked logs and local data beside its source
      When the developer archives it after Clean
      Then the ZIP keeps the logs and local data

    @wip
    Scenario: Deep clean before archiving keeps only what Git holds as source
      Given a project has untracked logs beside its tracked source
      When the developer archives it after Deep clean
      Then the ZIP holds the tracked source and private files are still left out
      And the logs are not in the ZIP

    Scenario: Work before the first commit is archived
      Given a new repository has untracked source and no commits
      When the developer archives the project
      Then the ZIP holds the latest source files

  Rule: The project folder is removed only after its ZIP is verified

    @wip
    Scenario: A verified archive frees the project's space
      Given a project is ready to archive
      When the developer confirms the archive
      Then a verified ZIP is in the archive folder under the project's name
      And the project folder is removed
      And the result shows the space reclaimed and the size of the ZIP

    Scenario Outline: A failed archive leaves the project in place
      Given a project is ready to archive
      When <failure> interrupts the archive
      Then no unverified ZIP is listed as a finished archive
      And the project folder is unchanged
      And the result explains what happened and what to do next

      Examples:
        | failure                  |
        | cancellation             |
        | a full destination drive |
        | a file changing mid-copy |
        | a corrupt ZIP            |

  Rule: Archiving rarely fails, and never without help

    @wip
    Scenario: A file that cannot be stored is left out, not fatal
      Given a project holds a file that a ZIP cannot store as it is
      When the developer archives the project
      Then the archive completes without that file
      And the result names the file and why it was left out
      And the project folder is kept so the file is not lost

    @wip
    Scenario: An old repository archives without errors
      Given an old repository with a large history and generated folders
      When the developer archives it
      Then the archive completes in one confirmation

    @wip
    Scenario: A real risk stops the archive with a next step
      Given a project contains a nested repository with unpushed work
      When the developer reviews the archive
      Then the review explains the risk in plain words
      And it offers a way to continue safely

    Scenario: Archive while a background check is running
      Given Projectarium is checking projects in the background
      When the developer archives a project
      Then the archive waits for the check and completes

    Scenario: Left-out files that cannot be recycled keep the folder
      Given a project has ignored logs that will not be in the ZIP
      And Windows cannot move them to the Recycle Bin
      When the developer archives it after Deep clean
      Then the project folder is kept with its logs
      And the result says why the folder was kept

    Scenario: A project that changes while it is packed stays where it was
      Given a project is being archived
      When one of its files changes before the folder is deleted
      Then the project folder is back in its place with the change
      And the result says why the folder was kept

  Rule: Archives stay findable and recoverable

    Scenario: An interrupted archive beside a completed one
      Given one verified archive and one unfinished archive
      When the developer opens Archive history
      Then the unfinished archive is shown separately
      And the verified archive can still be restored

    @pa_7_4
    Scenario: Retry only the failed archive
      Given one archive succeeded, one project was skipped and one archive failed
      When the developer reviews the queue result
      Then each project shows its outcome and the reason for any failure
      And only the failed project can be reviewed again

    @pa_7_4
    Scenario: Leave a retry without approving it
      Given the developer reopened a failed project from the queue summary
      When the developer closes the new review
      Then the failed project remains available in the summary
      And no new ZIP has been created

    @pa_7_4
    Scenario: Tell apart two archives of projects with the same name
      Given two projects with the same name from different roots were archived
      When the developer looks up that name in Archive history after restarting
      Then the archives are told apart by original path and archive date
      And the archive location can be opened without starting a restore

    Scenario: Restore an archive into a new folder
      Given a verified archive of a project
      When the developer restores it
      Then the source files appear in a new folder
      And no existing folder is overwritten
