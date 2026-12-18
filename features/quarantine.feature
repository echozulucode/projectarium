Feature: Quarantining reviewed artifacts
  As a developer
  I want to review exact generated files before moving them
  So that new or protected work remains in place

  Scenario: Deliberate selection
    Given a local checkout has untracked generated files
    When the developer opens the cleanup review
    Then no file is selected
    And no project files have changed

  Scenario: Confirming reviewed files
    Given the developer selected a generated file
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
