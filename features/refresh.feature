Feature: Keeping the library current
  As a developer
  I want reliable refresh results
  So that I can trust the library when a drive disconnects

  Scenario Outline: Incomplete scan
    Given a root has known projects
    When a refresh is <interrupted>
    Then the known projects remain searchable as stale

    Examples:
      | interrupted |
      | canceled    |
      | offline     |

  @indexing
  Scenario: A refresh in progress keeps projects usable
    Given a root has known projects that are current
    When a refresh is running
    Then the known projects stay current until the refresh ends

  Scenario: Manual refresh
    Given projects have been renamed, added and removed
    When a refresh succeeds
    Then the library reflects the current projects

  Scenario: Forced refresh
    Given an edit preserved the README size and modification time
    When the developer forces a refresh
    Then the new text replaces the old search result

  @pa_7_3
  Scenario: Keep choices separate from permission to move
    Given I am reviewing output from two selected projects
    When a background refresh finishes before I confirm
    Then the old review cannot move any files
    And both unchanged projects remain checked for a fresh review

  @pa_7_3
  Scenario: Retry a drive without starting over
    Given one of three roots was offline during refresh
    And the developer has filtered the results to older projects
    When the developer reconnects the drive and retries that root
    Then only the reconnected root is scanned again
    And its stale notice clears only after a successful scan
    And the older projects filter stays active
