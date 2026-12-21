@legacy
Feature: Quarantining reviewed artifacts
  As a developer
  I want to review the generated folders or files that will move
  So that new or protected work remains in place

  Legacy: the desktop no longer moves cleanup output into quarantine. Clean
  deletes build output and Deep clean uses the Recycle Bin. These scenarios
  cover the engine path and finding output moved by earlier versions.

  Scenario: Deliberate selection
    Given a local checkout has verified build output
    When the developer opens the cleanup review
    Then only verified output is selected
    And no project files have changed

  Scenario: Confirming reviewed files
    Given the developer selected a generated file for recoverable cleanup
    When the developer confirms the final review
    Then only that file moves into quarantine
    And a receipt records its original and new locations

  Scenario: Changed checkout
    Given the developer reviewed a generated directory
    And a new file appeared in it
    When the developer confirms the earlier review
    Then the stale review is refused
    And the new file remains in place

  Scenario: Reusing a confirmation
    Given a confirmed operation already finished
    When the developer repeats the confirmation
    Then no further files move

  Scenario: Quarantine the remaining Cargo output
    Given an earlier cleanup moved the empty build lock
    And the remaining target contains a verified cache tag, compiler diagnostics and incremental files
    When I choose quarantine for the target and confirm the move
    Then one receipt entry identifies the entire target
    And the original folder is recoverable in quarantine

  Scenario: Preserve output shared outside a build
    Given a build file also has a hard link outside its target
    When I review the project for cleanup
    Then the target cannot move

  Scenario: Honor a late keep marker
    Given I confirmed a verified folder for quarantine
    When a keep marker appears in the project during final verification
    Then the folder remains in place
    And no replacement is created in quarantine

  @pa_7_4
  Scenario: Locate a folder moved during an earlier cleanup
    Given I moved build output to quarantine and closed the receipt
    When I look up the project in cleanup history after restarting
    Then I can see the original path and the quarantine location
    And I can open the verified location to inspect the moved folder

  @pa_7_4
  Scenario: A different folder occupies the recorded location
    Given I found a moved folder in cleanup history
    And another folder replaced it after the list loaded
    When I try to inspect the moved folder
    Then I see that its identity could not be verified
    And no folder opens
