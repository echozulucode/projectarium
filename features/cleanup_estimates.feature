@PA-I66 @PA-I58
Feature: Remaining space after cleanup
  As a developer reclaiming disk space
  I want the remaining estimate to follow what cleanup actually removed
  So that the list shows what is still worth cleaning without measuring again

  Scenario: Completed folders leave the estimate
    Given a project offers several build folders
    When the developer cleans all of them
    Then the project's remaining estimate drops by what was removed
    And the project is marked for its next scheduled check

  Scenario: Failed and unchecked folders still count
    Given the developer cleans some of a project's folders
    And one chosen folder cannot be removed
    When the cleanup finishes
    Then the failed and unchosen folders remain in the estimate

  Scenario: A folder already gone reclaims nothing but leaves the estimate
    Given a reviewed build folder was removed outside Projectarium
    When the developer confirms the cleanup
    Then the folder is reported as already gone
    And it no longer counts toward the remaining estimate

  Scenario: Updated estimates survive a restart
    Given a cleanup updated a project's remaining estimate
    When the developer restarts Projectarium
    Then the same remaining estimate is shown
